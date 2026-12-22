# Both outcomes can supply the receiver. Keep fields distinct across
# branches, even when they have the same name in separate settings.
mkdir -p choices/{config,lib}
cp capture-config/mix.exs choices/
cat >choices/config/config.exs <<'EX'
import Config
config :subscribers, options: %{handler: Subscribers.Events, other: Subscribers.Other}
config :subscribers, alternate: %{handler: Subscribers.Other}
EX
cat >choices/lib/subscribers.ex <<'EX'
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
  def multi do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn flag -> if flag, do: Map.fetch!(opts, :handler), else: Map.fetch!(opts, :other) end
    Registry.dispatch(name, :event, {cb.(System.get_env("YES") == "true"), :record, [:multi]})
  end
  def cross do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = fn flag -> if flag, do: Map.fetch!(opts, :handler), else: Map.fetch!(alt, :handler) end
    Registry.dispatch(name, :event, {cb.(System.get_env("YES") == "true"), :record, [:cross]})
  end
  def fresh do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    now = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = fn flag -> if flag, do: Map.fetch!(now, :handler), else: Map.fetch!(alt, :handler) end
    Registry.dispatch(name, :event, {cb.(System.get_env("YES") == "true"), :record, [:fresh]})
  end
  def mixed do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn flag -> if flag, do: Map.fetch!(opts, :handler), else: Subscribers.Other end
    Registry.dispatch(name, :event, {cb.(System.get_env("YES") == "true"), :record, [Subscribers.Other]})
  end
  def varying do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn flag -> if flag, do: Map.fetch!(opts, :handler), else: String.to_atom(System.get_env("UNKNOWN", "NoSuchModule")) end
    Registry.dispatch(name, :event, {cb.(System.get_env("YES") == "true"), :record, [:varying]})
  end
  def swapped do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = if System.get_env("YES") != "true", do: (fn -> Map.fetch!(alt, :handler) end), else: (fn -> Map.fetch!(opts, :handler) end)
    Registry.dispatch(name, :event, {cb.(), :record, [:swapped]})
  end
  def updated do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    now = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = if System.get_env("YES") == "true", do: (fn -> Map.fetch!(now, :handler) end), else: (fn -> Map.fetch!(alt, :handler) end)
    Registry.dispatch(name, :event, {cb.(), :record, [:updated]})
  end
  def constant do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = if System.get_env("YES") == "true", do: (fn -> Map.fetch!(opts, :handler) end), else: (fn -> Subscribers.Other end)
    Registry.dispatch(name, :event, {cb.(), :record, [Subscribers.Other]})
  end
  def unknown do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = if System.get_env("YES") == "true", do: (fn -> Map.fetch!(opts, :handler) end), else: (fn -> String.to_atom(System.get_env("UNKNOWN", "NoSuchModule")) end)
    Registry.dispatch(name, :event, {cb.(), :record, [:unknown]})
  end
  def applied do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = if System.get_env("YES") == "true" do
      fn -> Map.fetch!(opts, :handler) end
    else
      fn -> Map.fetch!(alt, :handler) end
    end
    Registry.dispatch(name, :event, {apply(cb, []), :record, [:applied]})
  end
  def mismatch do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    alt = Application.fetch_env!(:subscribers, :alternate)
    cb = if System.get_env("YES") == "true" do
      fn -> Map.fetch!(opts, :handler) end
    else
      fn _unused -> Map.fetch!(alt, :handler) end
    end
    try do
      Registry.dispatch(name, :event, {apply(cb, []), :record, [:mismatch]})
    rescue
      BadArityError -> IO.puts("bad arity")
    end
  end
  def argument do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = fn flag -> if flag, do: Map.fetch!(opts, :handler), else: Map.fetch!(opts, :other) end
    Registry.dispatch(name, :event, {apply(cb, [System.get_env("YES") == "true"]), :record, [:argument]})
  end
  def partial do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    cb = if System.get_env("YES") == "true" do
      fn -> Map.fetch!(opts, :handler) end
    else
      fn -> String.to_atom(System.get_env("UNKNOWN", "NoSuchModule")) end
    end
    Registry.dispatch(name, :event, {apply(cb, []), :record, [:partial]})
  end
end
EX
cp -r choices missing-branch
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/' missing-branch/config/config.exs
cp -r choices missing-alternate
sed -i '3s/handler: Subscribers.Other/handler: Missing.Other/' missing-alternate/config/config.exs
cp -r choices missing-sibling
sed -i 's/other: Subscribers.Other/other: Missing.Sibling/' missing-sibling/config/config.exs

# The last three choose a closure before invoking it. Reverse the
# selector in swapped so the first branch captures the alternate map.
for entry in multi cross fresh mixed swapped updated constant applied mismatch argument; do
  project=choices
  case "$entry" in
    # A wrong arity raises before the alternate field can be read.
    mismatch)
      project=missing-alternate
      roles='[[2,42,"Elixir.Subscribers.Events"]]' ;;
    multi|argument) roles='[[2,42,"Elixir.Subscribers.Events"],[2,69,"Elixir.Subscribers.Other"]]' ;;
    cross|swapped|applied) roles='[[2,42,"Elixir.Subscribers.Events"],[3,44,"Elixir.Subscribers.Other"]]' ;;
    fresh)
      project=missing-branch
      roles='[[3,44,"Elixir.Subscribers.Other"],[30,73,"Elixir.Subscribers.Other"]]' ;;
    updated)
      project=missing-branch
      roles='[[3,44,"Elixir.Subscribers.Other"],[58,73,"Elixir.Subscribers.Other"]]' ;;
    constant) roles='[[2,42,"Elixir.Subscribers.Events"],[67,103,"Elixir.Subscribers.Other"]]' ;;
    mixed) roles='[[2,42,"Elixir.Subscribers.Events"],[39,68,"Elixir.Subscribers.Other"]]' ;;
  esac
  pkg=branch-$entry
  exn emit-rust "$project" --actor --entry "Subscribers.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for yes in true false; do
    if [[ $yes == true && $entry != fresh && $entry != updated ]]; then tag=events; else tag=other; fi
    if [[ $entry == mixed || $entry == constant ]]; then label=Subscribers.Other; else label=:$entry; fi
    if [[ $entry == mismatch && $yes == false ]]; then
      echo 'bad arity' >expected
    else
      echo "{:$tag, true, 42, $label}" >expected
    fi
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" YES="$yes" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

for scenario in branch.multi branch.cross branch.mixed sibling.multi alternate.cross alternate.fresh \
    branch.swapped alternate.swapped alternate.updated branch.constant \
    branch.applied alternate.applied branch.mismatch sibling.argument; do
  project=missing-${scenario%.*}
  entry=${scenario#*.}
  field=handler
  setting=options
  case "$project" in
    missing-branch) missing=Missing.Receiver ;;
    missing-sibling) missing=Missing.Sibling; field=other ;;
    missing-alternate) missing=Missing.Other; setting=alternate ;;
  esac
  sed "s/MyApp.Handler/$missing/g;s/:my_app, :handler)/:subscribers, :$setting, key path [:$field])/" \
    expected-config-error >expected
  if exn check "$project" --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted $missing in $scenario" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# One known path cannot justify dropping an unbounded alternative.
for entry in varying unknown partial; do
  if exn check choices --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo 'accepted an unbounded Registry callback' >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-REGISTRY-UNSUPPORTED" and
    .message == "Registry.dispatch needs a known set of callback modules"'
done

# A literal return must have an implementation of the requested export.
for invalid in Missing.Mod nil Subscribers; do
  project=callback-$invalid
  cp -r choices "$project"
  sed -i 's/fn -> Subscribers.Other end/fn -> '"$invalid"' end/' "$project/lib/subscribers.ex"
  if exn check "$project" --actor --entry Subscribers.constant/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted $invalid.record/2" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e --arg target "$invalid.record/2" '
    .code == "EXN-CALL" and .message == ("no native definition or adapter for " + $target)'
done

# Check the same closure dispatch through the public OTP startup APIs.
# A registered Erlang call places its name before the module argument.
mkdir -p otp-closures/{config,lib}
cat >otp-closures/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >otp-closures/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
config :my_app, :tree, %{root: MyApp.Tree, label: MyApp.Tree}
EX
cat >otp-closures/lib/main.ex <<'EX'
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
  def choose do
    opts = Application.fetch_env!(:my_app, :map)
    cb = if System.get_env("SECOND") == "yes" do
      fn -> Map.fetch!(opts, :next) end
    else
      fn -> Map.fetch!(opts, :callback) end
    end
    {:ok, pid} = GenServer.start(cb.(), :choose)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def direct do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :direct)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def stored do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    saved = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(saved, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :stored)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unknown do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    saved = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(saved, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :unknown)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unrelated do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :label, value))
    saved = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(saved, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :unrelated)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def otp do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = :gen_server.start({:local, :callback}, apply(cb, []), :otp, [])
    IO.inspect({Process.whereis(:callback) == pid, :sys.get_state(pid)})
    :gen_server.stop(pid)
  end
  def tree do
    opts = Application.fetch_env!(:my_app, :tree)
    cb = fn -> Map.fetch!(opts, :root) end
    {:ok, pid} = Supervisor.start_link(cb.(), :tree, name: :tree)
    IO.inspect(Process.whereis(:tree) == pid)
    Supervisor.stop(pid)
  end
  def erltree do
    opts = Application.fetch_env!(:my_app, :tree)
    cb = fn -> Map.fetch!(opts, :root) end
    {:ok, pid} = :supervisor.start_link({:local, :tree}, cb.(), :erltree)
    IO.inspect(Process.whereis(:tree) == pid)
    Supervisor.stop(pid)
  end
  def live_server do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :map), :callback) end
    GenServer.start(cb.(), :unknown)
  end
  def partial_server do
    opts = Application.fetch_env!(:my_app, :map)
    cb = if System.get_env("YES") == "true" do
      fn -> Map.fetch!(opts, :callback) end
    else
      fn -> String.to_atom(System.get_env("MOD", "NoSuchModule")) end
    end
    GenServer.start(cb.(), :unknown)
  end
  def live_supervisor do
    opts = Application.fetch_env!(:my_app, :tree)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :tree, Map.put(opts, :root, value))
    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :tree), :root) end
    Supervisor.start_link(cb.(), :unknown)
  end
  def partial_supervisor do
    opts = Application.fetch_env!(:my_app, :tree)
    cb = if System.get_env("YES") == "true" do
      fn -> Map.fetch!(opts, :root) end
    else
      fn -> String.to_atom(System.get_env("MOD", "NoSuchModule")) end
    end
    Supervisor.start_link(cb.(), :unknown)
  end
end
defmodule MyApp.Tree do
  use Supervisor
  @impl true
  def init(label) do
    IO.inspect(label)
    Supervisor.init([], strategy: :one_for_one)
  end
end
EX
cp -r otp-closures otp-missing
sed -i 's/callback: MyApp.First/callback: Missing.Target/;s/root: MyApp.Tree/root: Missing.Tree/' otp-missing/config/config.exs
for entry in choose direct stored unrelated otp tree erltree; do
  project=otp-closures
  roles='[[2,35,"Elixir.MyApp.First"]]'
  case "$entry" in
    choose) roles='[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]' ;;
    stored) project=otp-missing; roles='[[37,65,"Elixir.MyApp.Second"]]' ;;
    tree|erltree) roles='[[3,32,"Elixir.MyApp.Tree"]]' ;;
  esac
  pkg=otp-closure-$entry
  exn emit-rust "$project" --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for second in no yes; do
    if [[ $second == yes && $entry != choose ]]; then continue; fi
    case "$entry.$second" in
      choose.yes|stored.no) echo "{:second, :$entry}" ;;
      otp.no) echo '{true, {:first, :otp}}' ;;
      tree.no|erltree.no) printf ':%s\ntrue\n' "$entry" ;;
      *) echo "{:first, :$entry}" ;;
    esac >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" SECOND="$second" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

for entry in choose direct unrelated otp tree erltree unknown; do
  project=otp-missing
  case "$entry" in
    tree|erltree)
      sed 's/MyApp.Handler/Missing.Tree/g;s/:handler)/:tree, key path [:root])/' expected-config-error >expected ;;
    unknown)
      project=otp-closures
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
    *)
      sed 's/MyApp.Handler/Missing.Target/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
  esac
  if exn check "$project" --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid OTP callback for $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# Repeat both closure invocation forms. A runtime value written into
# configuration needs the exact path. A separate branch that synthesizes
# an atom independently of configuration has no such path.
cp -r otp-closures otp-apply
sed -i '/def live_server do/,$s/cb\.(), :unknown/apply(cb, []), :unknown/g' otp-apply/lib/main.ex
test "$(grep -Fc 'apply(cb, []), :unknown' otp-apply/lib/main.ex)" = 4
for project in otp-closures otp-apply; do
  for entry in live_server live_supervisor partial_server partial_supervisor; do
    case "$entry" in
      live_server)
        sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
      live_supervisor)
        sed 's|config/runtime.exs|An application write|;s/:directory)/:tree, key path [:root])/' expected-unbounded-directory >expected ;;
      partial_server)
        echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected ;;
      partial_supervisor)
        echo 'error[EXN-SUPERVISOR]: expected a supervisor callback module' >expected ;;
    esac
    if exn check "$project" --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted unbounded callback for $project.$entry" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected actual
  done
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-closure-defaults.sh"
