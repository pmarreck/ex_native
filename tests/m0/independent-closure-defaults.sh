# The default is evaluated even when the key exists. Only mark the
# alias returned by the helper if the default can reach dispatch.
mkdir -p callback-lookup/{config,lib}
cat >callback-lookup/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >callback-lookup/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
EX
cat >callback-lookup/lib/main.ex <<'EX'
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
  def fallback do
    IO.puts("evaluated default")
    MyApp.Second
  end
  def optional do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :callback, fallback()) end
    {:ok, pid} = GenServer.start(cb.(), :optional)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def erlang do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> :maps.get(:callback, opts, fallback()) end
    {:ok, pid} = :gen_server.start(apply(cb, []), :erlang, [])
    IO.inspect(:sys.get_state(pid))
    :gen_server.stop(pid)
  end
  def captured do
    opts = Application.fetch_env!(:my_app, :map)
    mod = Map.get(opts, :callback, fallback())
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :captured)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    {:ok, pid} = GenServer.start(cb.(), :live)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def no_default do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :no_default)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def absent do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :absent, String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))) end
    GenServer.start(cb.(), :absent)
  end
  def snapshot do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :callback, fallback()) end
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.First))
    {:ok, pid} = GenServer.start(cb.(), :snapshot)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def calltime do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.First))
    {:ok, pid} = GenServer.start(cb.(), :calltime)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unknown do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, Map.put(opts, :callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    {:ok, pid} = GenServer.start(cb.(), :unknown)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def irrelevant do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, Map.put(opts, :label, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    {:ok, pid} = GenServer.start(cb.(), :irrelevant)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def later do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    {:ok, pid} = GenServer.start(cb.(), :later)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inserted do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.First))
    {:ok, pid} = GenServer.start(apply(cb, []), :inserted)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def replacement do
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, %{callback: MyApp.First, retries: 2, label: MyApp.First})
    {:ok, pid} = GenServer.start(apply(cb, []), :replacement)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def whole do
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, fallback()) end
    Application.put_env(:my_app, :map, %{callback: MyApp.First})
    {:ok, pid} = GenServer.start(cb.(), :whole)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  defp indirect, do: fallback()
  def omitted do
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, indirect()) end
    Application.put_env(:my_app, :map, %{label: MyApp.First, retries: 3})
    {:ok, pid} = GenServer.start(cb.(), :omitted)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unknown_map do
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second) end
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    Application.put_env(:my_app, :map, %{callback: value, retries: 2})
    GenServer.start(cb.(), :unknown_map)
  end
  def missing_map do
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second) end
    Application.put_env(:my_app, :map, %{callback: Missing.Provider})
    GenServer.start(cb.(), :missing_map)
  end
  def capture do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :capture)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inline do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, if(System.get_env("SECOND") == "yes", do: :next, else: :callback)) end
    {:ok, pid} = GenServer.start(cb.(), :inline)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def forward do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn k -> :maps.get(k, opts, MyApp.Second) end
    {:ok, pid} = GenServer.start(apply(cb, [key]), :forward)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def positioned do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn _, k -> :maps.get(k, opts, MyApp.Second) end
    {:ok, pid} = GenServer.start(apply(cb, [:retries, key]), :positioned)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    after_write = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(after_write, key) end
    {:ok, pid} = GenServer.start(cb.(), :saved)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def anykey do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "callback"))
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :anykey)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def prefetch do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    module = Map.fetch!(opts, key)
    cb = fn -> module end
    {:ok, pid} = GenServer.start(cb.(), :prefetch)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def put do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.First))
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :map), :callback) end
    {:ok, pid} = GenServer.start(cb.(), :put)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def literal do
    Application.put_env(:my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 1})
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :map), :callback) end
    {:ok, pid} = GenServer.start(cb.(), :literal)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def bad do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :map), :callback) end
    {:ok, pid} = GenServer.start(cb.(), :bad)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def omit do
    Application.put_env(:my_app, :map, %{label: MyApp.First, retries: 1})
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second) end
    {:ok, pid} = GenServer.start(cb.(), :omit)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def before do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Target))
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :map), :callback) end
    {:ok, pid} = GenServer.start(cb.(), :before)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def mixed do
    if System.get_env("N") == "yes" do
      Application.put_env(:my_app, :map, %{callback: 3})
    else
      Application.put_env(:my_app, :map, %{callback: MyApp.First})
    end
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, MyApp.Second) end
    {:ok, pid} = GenServer.start(cb.(), :mixed)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def skipped do
    opts = Application.fetch_env!(:my_app, :map)
    key = hd(tl(tl([:callback, :label, :next])))
    {:ok, pid} = GenServer.start(Map.fetch!(opts, key), :skipped)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def picked do
    opts = Application.fetch_env!(:my_app, :map)
    key = hd(tl(tl([:label, :callback, :next])))
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :picked)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def destructure do
    opts = Application.fetch_env!(:my_app, :map)
    key = (case [:label, :callback, :next] do [_, _, v] -> v; _ -> :next end)
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :destructure)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def selected do
    opts = Application.fetch_env!(:my_app, :map)
    key = hd(tl(tl([:callback, :label, if(System.get_env("SECOND") == "yes", do: :next, else: :callback)])))
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :selected)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def active do
    opts = Application.fetch_env!(:my_app, :map)
    key = hd(tl(tl([:label, :next, :callback])))
    cb = fn -> Map.fetch!(opts, key) end
    {:ok, pid} = GenServer.start(cb.(), :active)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
cp -r callback-lookup callback-empty
sed -i 's/callback: MyApp.First, //' callback-empty/config/config.exs
cp -r callback-lookup callback-missing
sed -i 's/callback: MyApp.First/callback: Missing.Target/' callback-missing/config/config.exs

for project in callback-lookup callback-empty callback-missing; do
  case "$project" in
    callback-lookup) entries=(optional erlang captured live no_default capture inline forward positioned prefetch put literal omit skipped selected) ;;
    callback-empty) entries=(optional erlang captured live snapshot calltime irrelevant later inserted replacement whole omitted put literal omit) ;;
    callback-missing) entries=(live picked destructure) ;;
  esac
  for entry in "${entries[@]}"; do
    case "$project.$entry" in
      *.skipped) label=second; roles='[[2,54,"Elixir.MyApp.Second"]]' ;;
      *.picked|*.destructure) label=second; roles='[[2,57,"Elixir.MyApp.Second"]]' ;;
      *.selected|*.capture|*.inline|*.forward|*.positioned|*.prefetch) label=first; roles='[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]' ;;
      *.put) label=first; roles='[[205,65,"Elixir.MyApp.First"]]' ;;
      *.literal) label=first; roles='[[212,52,"Elixir.MyApp.First"]]' ;;
      *.omit) label=second; roles='[[228,74,"Elixir.MyApp.Second"]]' ;;
      *.live) label=second; roles='[[45,65,"Elixir.MyApp.Second"]]' ;;
      *.calltime) label=first; roles='[[74,65,"Elixir.MyApp.First"]]' ;;
      *.inserted) label=first; roles='[[106,65,"Elixir.MyApp.First"]]' ;;
      *.replacement) label=first; roles='[[113,52,"Elixir.MyApp.First"]]' ;;
      *.whole) label=first; roles='[[120,52,"Elixir.MyApp.First"]]' ;;
      callback-empty.*) label=second; roles='[[19,5,"Elixir.MyApp.Second"]]' ;;
      *) label=first; roles='[[2,35,"Elixir.MyApp.First"]]' ;;
    esac
    pkg=$project-$entry
    exn emit-rust "$project" --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
    jq -e --argjson roles "$roles" '
      ([.[] | select(.config_receiver or .receiver_argument) |
        [.line,.column,.atom]] | sort) == $roles
    ' "$pkg/source-aliases.json"
    build_independent_program "$pkg"
    {
      case "$entry" in
        no_default|put|literal|omit|picked|skipped|destructure|selected|capture|inline|forward|positioned|prefetch) ;;
        *) echo 'evaluated default' ;;
      esac
      printf '{:%s, :%s}\n' "$label" "$entry"
    } >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
      case "$entry" in
        selected|capture|inline|forward|positioned|prefetch)
          printf '{:second, :%s}\n' "$entry" >second
          env -i PATH=/unavailable SECOND=yes EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
          test ! -s stderr
          diff -u second actual ;;
      esac
    done
  done
done

for entry in optional erlang captured no_default unknown absent unknown_map missing_map capture inline forward positioned prefetch saved anykey bad before mixed active; do
  project=callback-missing
  case "$entry" in
    missing_map)
      project=callback-empty
      sed 's/MyApp.Handler/Missing.Provider/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    before)
      project=callback-empty
      sed 's/MyApp.Handler/Missing.Target/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    anykey|mixed)
      project=callback-lookup
      echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected ;;
    unknown|unknown_map|saved|bad)
      project=callback-empty
      if [[ $entry == saved ]]; then project=callback-lookup; fi
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
    absent)
      project=callback-empty
      echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected ;;
    *)
      sed 's/MyApp.Handler/Missing.Target/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
  esac
  if exn check "$project" --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid lookup for $project.$entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done
source "$(dirname "${BASH_SOURCE[0]}")/independent-fetch-callbacks.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-fetch-snapshots.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-fetch-defaults.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-runtime-fetch.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-read-order.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-callback-message.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-mailbox.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-server-self.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-map-rows.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-pair-rows.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-written-pairs.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-local-pairs.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-mixed.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-refill.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-forwarded.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-scalars.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-absent.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-backup.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-remote.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-incoming.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-projected.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-updates.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-bound.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-present.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-numeric.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-slots.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-entries.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-branches.sh"
source "$(dirname "${BASH_SOURCE[0]}")/independent-config-endpoints.sh"
