#!/usr/bin/env bash
# Compare each callback and match specification on the actor backend.
set -euo pipefail
source "$1"
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "$out"
mkdir -p subscribers/lib subscribers/config
cat > subscribers/mix.exs <<'EX'
defmodule Subscribers.MixProject do
  use Mix.Project
  def project, do: [app: :subscribers, version: "0.1.0"]
end
EX
cat > subscribers/config/config.exs <<'EX'
import Config
config :subscribers, targets: [{Subscribers.Events, :record}, {Subscribers.Events, :label}]
EX
cat > subscribers/lib/subscribers.ex <<'EX'
defmodule Subscribers.Events do
  def record([{pid, value}], label), do: IO.inspect({pid == self(), value, label})
end

defmodule Subscribers do
  def main do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    [{module, function}, {label, _}] = Application.fetch_env!(:subscribers, :targets)
    :ok = Registry.dispatch(name, :event, {module, function, [label]})
    :ok = forward(name, module, function, label)
    :ok = forward(name, Subscribers.Events, :record, Subscribers.Events)
    :ok = Registry.dispatch(name, :event, {Subscribers.Events, :record, [Subscribers.Events]})
  end

  defp forward(name, module, function, label) do
    Registry.dispatch(name, :event, {module, function, [label]}, parallel: false)
  end
end
EX

if [[ $mode == oracle ]]; then
  (cd subscribers && mix compile)
fi
observe subscribers actor Subscribers.main registered
test "$(grep -Fxc '{true, 42, Subscribers.Events}' "$out/registered")" = 4

if [[ $mode == rust ]]; then
  exn explain-reachability subscribers --actor >registry.json
  jq -e '
    [.source_aliases[] | select(.atom == "Elixir.Subscribers.Events")] |
    (map(select(.config_path)) | sort_by(.column) | map(.config_receiver) == [true, false]) and
    (map(select(.role == "value")) | sort_by(.line, .column) | map(.receiver_argument) == [true, false, true, false])
  ' registry.json
  sed -i 's/^defmodule Subscribers.Events do/defmodule Subscribers.Other do/' subscribers/lib/subscribers.ex
  if exn check subscribers --actor >stdout 2>stderr; then
    echo 'missing Registry callback module accepted' >&2
    exit 1
  fi
  grep -F 'error[EXN-CONFIG-MODULE]' stderr
fi

mkdir -p selections/lib
cat > selections/mix.exs <<'EX'
defmodule Selections.MixProject do
  use Mix.Project
  def project, do: [app: :selections, version: "0.1.0"]
end
EX
cat > selections/lib/selections.ex <<'EX'
defmodule Selections do
  defp nested(name) do
    {:ok, _} = Registry.register(name, :nested, {:data, [42], %{key: 73}})
    spec = for key <- [:nested] do
      {{key, :_, {:data, [:"$1"], %{key: :"$2"}}}, [], [{{:"$2", :"$1"}}]}
    end
    IO.inspect(Registry.select(name, spec))
    IO.inspect(Registry.count_select(name, spec))
    :ok = Registry.unregister(name, :nested)
  end

  defp invalid(name, spec) do
    try do
      IO.inspect(Registry.select(name, spec))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
    try do
      IO.inspect(Registry.count_select(name, spec))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp apply_spec(name, spec), do: Registry.select(name, spec)

  defp forwarded(name) do
    one = [{{:first, :_, :"$1"}, [], [:"$1"]}]
    IO.inspect(apply_spec(name, one))
    IO.inspect(apply_spec(name, choose(:second, 71)))
    IO.inspect({
      apply_spec(name, [{{:first, :_, :"$1"}, [], [:"$4294967297"]}]) === [42],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [:"$2147483648"]}]) === [:"$2147483648"],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [{:is_integer, :"$1"}, :"$1"]}]) === [42],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [{:element, 1, :"$1"}, :"$1"]}]) === [42],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [:"$01"]}]) === [:"$01"],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [:"$$"]}]) === [[42]],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [:"$_"]}]) === [{:first, {self(), 42}}],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [{:const, :"$1"}]}]) === [:"$1"],
      apply_spec(name, [{{:first, :_, :"$1"}, [], [{{:test, :"$1"}}]}]) === [{:test, 42}]
    })
    many = for key <- [:first, :second], do: {{key, :_, :"$1"}, [], [:"$1"]}
    IO.inspect(Enum.sort(Registry.select(name, many)))
    IO.inspect(Registry.count_select(name, for(key <- [:first, :second], do: {{key, :_, :_}, [], [true]})))
  end

  defp combined(name) do
    tail = choose(:second, 71)
    first = [{{:first, :_, :"$1"}, [], [:"$1"]}]
    both = first ++ tail
    IO.inspect(Enum.sort(Registry.select(name, both)))
    IO.inspect(Enum.sort(Registry.select(name, [{{:first, :_, :"$1"}, [], [:"$1"]} | tail])))
    IO.inspect(Registry.select(name, choose(:first, 41) ++ choose(:first, 40)))
    IO.inspect(Registry.count_select(name, count_above(71) ++ count_above(39)))
  end

  defp choose_operator(name, n) do
    op = if Registry.count(name) == n, do: :andalso, else: :is_integer
    project(name, {op, 84})
  end

  defp choose_list_operation(name, n) do
    operation = if Registry.count(name) == n, do: :hd, else: :tl
    project(name, {operation, [:"$1", :tail]})
  end

  defp count_choice(name, n) do
    op = if Registry.count(name) == n, do: :const, else: :is_integer
    Registry.count_select(name, [{{:_, :_, :"$1"}, [], [{op, :"$1"}]}])
  end

  defp expressions(name) do
    IO.inspect({:counts, count_choice(name, 2), count_choice(name, 3)})
    IO.inspect({
      project(name, {if(Registry.count(name) == 2, do: :const, else: :is_integer), 84}),
      project(name, {if(Registry.count(name) == 3, do: :const, else: :is_integer), 84}),
      project(name, {if(Registry.count(name) == 2, do: :const, else: :hd), [:"$1"]}),
      project(name, {if(Registry.count(name) == 3, do: :const, else: :hd), [:"$1"]})
    })
    IO.inspect({choose_list_operation(name, 2), choose_list_operation(name, 3)})
    IO.inspect(Registry.select(name, [{{:first, :_, :"$1"}, [], [
      {{{:hd, [:"$1"]}, {:tl, [:item, :"$1"]}, {:map_get, :key, %{key: :"$1"}},
        {:hd, []}, {:tl, []}, {:map_get, :missing, %{key: 84}}}}
    ]}]))
    IO.inspect({project(name, {:hd, [:"$1"]}), project(name, {:tl, [:item, :"$1"]})})
    IO.inspect(project(name, {:map_get, :key, %{key: :"$1"}}))
    IO.inspect(project(name, {:map_get, :key, {:const, %{key: :"$1"}}}))
    slot = if Registry.count(name) == 2, do: :"$1", else: :"$2"
    IO.inspect(Registry.select(name, [{{:first, :_, slot}, [], [:"$$"]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, slot}, [], [{:orelse, false, slot}]}]))
    IO.inspect({choose_operator(name, 2), choose_operator(name, 3), project(name, {:orelse, :"$1"})})
    IO.inspect(Registry.select(name, [{{:first, :_, :_}, [{:andalso, true, 84}], [true]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, :_}, [{:orelse, true, {:element, 1, 0}}], [true]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, :_}, [], [
      {{[{:element, 1, 0}], %{bad: {:element, 1, 0}}}}
    ]}]))
    IO.inspect({
      project(name, {:element, 1, {{:"$1", :ignored}}}),
      project(name, {:element, 2, {{:"$1", :ignored}}}),
      project(name, {:element, 3, {{:"$1", :ignored}}})
    })
    IO.inspect(apply_spec(name, [{{:first, :_, :"$1"}, [], [{:element, 2, {{:ok, :"$1"}}}]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, :"$1"}, [], [{:element, :"$1", {{1}}}]}]))
  end

  defp predicates(name) do
    op = if Registry.count(name) == 2, do: :is_integer, else: :is_atom
    IO.inspect({
      project(name, {op, 84}),
      project(name, {:andalso, true, :"$1"}),
      project(name, {:orelse, false, {:const, :"$1"}}),
      project(name, {:andalso, true, true, 84})
    })
    spec = for key <- [:first], do: {{key, :_, :"$1"}, [], [{:orelse, false, :"$1"}]}
    IO.inspect(Registry.select(name, spec))
    IO.inspect(Registry.select(name, [{{:first, :_, :"$1"}, [], [
      {{{:andalso, :"$1"}, {:orelse, false, 84}, {:andalso, 1, true},
        {:and, true, 84}, {:or, false, 84}, {:orelse, true, {:element, 1, 0}},
        {:andalso, false, {:element, 1, 0}}}}
    ]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, :_}, [], [
      {{{:element, 1, 0}, {:element, 0, {{1}}}, {:is_atom, {:element, 1, 0}},
        {:andalso, true, {:element, 2, {{1}}}}, {:is_atom, {:andalso, 84, 1}}}}
    ]}]))
    IO.inspect(Registry.select(name, [{{:first, :_, :_}, [{:is_atom, {:element, 1, 0}}], [true]}]))
    IO.inspect({
      Registry.count_select(name, [{{:_, :_, :"$1"}, [], [{:andalso, true, :"$1"}]}]),
      Registry.count_select(name, [{{:_, :_, :"$1"}, [], [{:orelse, false, {:is_integer, :"$1"}}]}])
    })
  end

  defp project(name, result) do
    Registry.select(name, [{{:first, :_, :"$1"}, [], [result]}])
  end

  defp inline(name, which, threshold) do
    specification = case which do
      :first -> [{{:first, :_, :"$1"}, [{:>, :"$1", threshold}], [:"$1"]}]
      _ -> choose(which, threshold)
    end
    IO.inspect(Registry.select(name, specification))
  end

  def main do
    name = :jobs
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :first, 42)
    {:ok, _} = Registry.register(name, :second, 73)
    run(name, :first, 41)
    run(name, :second, 74)
    run(name, :second, 71)
    inline(name, :first, 40)
    inline(name, :second, 71)
    combined(name)
    forwarded(name)
    predicates(name)
    expressions(name)
    invalid(name, [:bad])
    invalid(name, [{{:_, :_}, [], [true]}])
    invalid(name, [{{:_, :_, :_}, [], [true]}, :bad])
    invalid(:missing, [:bad])
    invalid(name, [])
    nested(name)
    IO.inspect({
      project(name, :"$1") === [42],
      project(name, :"$$") === [[42]],
      project(name, :"$_") === [{:first, {self(), 42}}],
      project(name, :plain) === [:plain],
      project(name, 84) === [84]
    })
    selected = choose(:first, 39)
    saved = selected
    selected = choose(:second, 72)
    IO.inspect(Registry.select(name, saved))
    IO.inspect(Registry.select(name, selected))
    IO.inspect({project(name, {:const, 84}) === [84], project(name, {:const, :"$1"}) === [:"$1"]})
    IO.inspect(Registry.count_select(name, count_above(42)))
    :ok = Registry.unregister_match(name, :first, :"$1", at_least(43))
    IO.inspect(Registry.count(name))
    :ok = Registry.unregister_match(name, :first, :"$1", at_least(42))
    IO.inspect(Registry.count(name))
  end

  defp run(name, which, threshold) do
    IO.inspect(Registry.select(name, choose(which, threshold)))
  end

  defp choose(which, threshold) do
    IO.inspect({:choose, which, threshold})
    case which do
      :first -> [{{:first, :_, :"$1"}, [{:>, :"$1", threshold}], [:"$1"]}]
      _ -> [{{:"$1", :_, :"$2"}, [{:>, :"$2", threshold}], [:"$1"]}]
    end
  end

  defp count_above(n), do: [{{:_, :_, :"$1"}, [{:>, :"$1", n}], [true]}]
  defp at_least(n), do: [{:>=, :"$1", n}]
end
EX

if [[ $mode == oracle ]]; then
  (cd selections && mix compile)
fi
observe selections actor Selections.main selections-output
diff -u - "$out/selections-output" <<'EXPECTED'
{:choose, :first, 41}
~c"*"
{:choose, :second, 74}
[]
{:choose, :second, 71}
[:second]
~c"*"
{:choose, :second, 71}
[:second]
{:choose, :second, 71}
[42, :second]
[42, :second]
{:choose, :first, 41}
{:choose, :first, 40}
~c"*"
2
~c"*"
{:choose, :second, 71}
[:second]
{true, true, true, true, true, true, true, true, true}
~c"*I"
2
{[true], ~c"*", [:"$1"], ~c"T"}
~c"*"
[{42, 84, :EXIT, :EXIT, :EXIT, true, false}]
[{:EXIT, :EXIT, true, :EXIT, true}]
[]
{0, 2}
{:counts, 0, 2}
{~c"T", [true], [[:"$1"]], ~c"*"}
{~c"*", [[:tail]]}
[{42, ~c"*", 42, :EXIT, :EXIT, :EXIT}]
{~c"*", [~c"*"]}
~c"*"
[:"$1"]
[~c"*"]
~c"*"
{~c"T", [true], ~c"*"}
[]
[true]
[{[:EXIT], %{bad: :EXIT}}]
{~c"*", [:ignored], [:EXIT]}
~c"*"
[:EXIT]
invalid match specification in Registry.select/2: [:bad]
invalid match specification in Registry.count_select/2: [:bad]
invalid match specification in Registry.select/2: [{{:_, :_}, [], [true]}]
invalid match specification in Registry.count_select/2: [{{:_, :_}, [], [true]}]
invalid match specification in Registry.select/2: [{{:_, :_, :_}, [], [true]}, :bad]
invalid match specification in Registry.count_select/2: [{{:_, :_, :_}, [], [true]}, :bad]
unknown registry: :missing
unknown registry: :missing
[]
0
[{73, 42}]
0
{true, true, true, true, true}
{:choose, :first, 39}
{:choose, :second, 72}
~c"*"
[:second]
{true, true}
1
2
1
EXPECTED

mkdir -p locks/lib
cat > locks/mix.exs <<'EX'
defmodule LockFixture.MixProject do
  use Mix.Project
  def project, do: [app: :lock_fixture, version: "0.1.0"]
end
EX
cat > locks/lib/locks.ex <<'EX'
defmodule LockFixture do
  def main do
    {:ok, _} = Registry.start_link(keys: :unique, name: :ordered_jobs)
    run(:release)
    run(:exit)
  end

  defp run(mode) do
    parent = self()
    owner = spawn(fn ->
      Registry.lock(:ordered_jobs, :job, fn ->
        {:monitored_by, [server]} = Process.info(self(), :monitored_by)
        send(parent, {:held, server})
        receive do :release -> :ok end
      end)
    end)
    server = receive do {:held, pid} -> pid end
    first = enqueue(parent, server, :first)
    second = enqueue(parent, server, :second)
    third = enqueue(parent, server, :third)
    case mode do
      :exit ->
        terminate(second)
        terminate(owner)
        grant(first)
        grant(third)
      _ ->
        send(owner, :release)
        grant(first)
        grant(second)
        grant(third)
    end
    :ok = Registry.lock(:ordered_jobs, :job, fn -> :ok end)
    IO.inspect(mode)
  end

  defp enqueue(parent, server, label) do
    waiter = spawn(fn ->
      Registry.lock(:ordered_jobs, :job, fn ->
        send(parent, {:acquired, self(), label})
        receive do :release -> :ok end
      end)
    end)
    await_request(server, waiter)
    waiter
  end

  defp await_request(server, waiter) do
    # Each observation runs in a separate process, so a blocked caller
    # always yields to the worker even with a single scheduler.
    parent = self()
    spawn(fn -> send(parent, {:queued, QueueProbe.present?(server, waiter)}) end)
    receive do
      {:queued, true} -> :ok
      {:queued, false} -> await_request(server, waiter)
    end
  end

  defp grant(expected) do
    # Receive the first grant, without selecting on the expected PID.
    receive do
      {:acquired, pid, label} ->
        IO.inspect({label, pid == expected})
        send(pid, :release)
    end
  end

  defp terminate(pid) do
    monitor = Process.monitor(pid)
    Process.exit(pid, :kill)
    receive do {:DOWN, ^monitor, :process, ^pid, :killed} -> :ok end
  end
end

defmodule LinkedMessages do
  def main do
    Process.flag(:trap_exit, true)
    owner = self()
    expected = spawn_link(fn ->
      send(owner, {:acquired, self(), :first})
      send(owner, {:delivered, self(), %{one: 1, two: 2}})
      exit(%{one: 3, two: 4})
    end)
    receive do
      {:acquired, pid, label} -> IO.inspect({label, pid == expected})
    end
    # Select the exit first, leaving the ordinary message in the mailbox.
    receive do
      {:EXIT, ^expected, %{one: value}} -> IO.inspect({:exit, value})
    end
    receive do
      {:delivered, ^expected, %{one: value}} -> IO.inspect({:delivered, value})
    end
  end
end
EX

# Only the observation mechanism differs. OTP exposes the partition
# state through sys. Native GenServer queues each request under the same
# lock that makes its call monitor visible to Process.info.
if [[ $mode == oracle ]]; then
  cat >locks/lib/probe.ex <<'EX'
defmodule QueueProbe do
  def present?(server, waiter) do
    {_, locks, _} = :sys.get_state(server)
    Enum.any?(:queue.to_list(Map.fetch!(locks, :job)), fn {pid, _} -> pid == waiter end)
  end
end
EX
  (cd locks && mix compile)
else
  cat >locks/lib/probe.ex <<'EX'
defmodule QueueProbe do
  def present?(server, waiter) do
    case Process.info(waiter, :monitors) do
      {:monitors, [{:process, ^server}]} -> true
      _ -> false
    end
  end
end
EX
fi
observe locks actor LockFixture.main lock-order
diff -u - "$out/lock-order" <<'EXPECTED'
{:first, true}
{:second, true}
{:third, true}
:release
{:first, true}
{:third, true}
:exit
EXPECTED

# Ensure the protocol does not assume a particular scheduler count.
for count in 1 2 4; do
  result="$out/lock-order-$count"
  if [[ $mode == oracle ]]; then
    (cd locks && ERL_FLAGS="+S $count:$count" mix run --no-start --no-compile -e 'Logger.configure(level: :none); LockFixture.main()') >"$result"
  else
    env -i PATH=/unavailable EXN_WORKER_THREADS="$count" lock-order/target/debug/exnative-application >"$result"
  fi
  cmp "$out/lock-order" "$result"
done

observe locks actor LinkedMessages.main linked-messages
diff -u - "$out/linked-messages" <<'EXPECTED'
{:first, true}
{:exit, 3}
{:delivered, 1}
EXPECTED

if [[ $mode == rust ]]; then
  # An unbounded operator can request a decoder that the compiler did
  # not generate. Keep the pre-emission diagnostic for that case.
  sed -i 's/project(name, 84)/project(name, {String.to_existing_atom(System.get_env("EXN_MATCH_OPERATOR", "const")), 84})/' selections/lib/selections.ex
  if exn check selections --actor >stdout 2>stderr; then
    echo 'unresolved Registry.select result accepted' >&2
    exit 1
  fi
  grep -F 'error[EXN-REGISTRY-UNSUPPORTED]' stderr
  grep -F 'cannot determine the match result type' stderr
fi
