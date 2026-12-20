defmodule NativeRegistryParallelContract do
  def main do
    registry = :native_parallel_registry
    {:ok, _} = Registry.start_link(keys: {:duplicate, :pid}, name: registry, partitions: 4)
    {:ok, first} = Registry.register(registry, :article, 10)
    {:ok, ^first} = Registry.register(registry, :article, 11)

    parent = self()

    {worker, monitor} =
      spawn_monitor(fn ->
        {:ok, partition} = Registry.register(registry, :article, 40)
        send(parent, {:registered, self(), partition})

        receive do
          :finish -> :ok
        end
      end)

    expected =
      receive do
        {:registered, ^worker, partition} when partition === first -> [[10, 11, 40]]
        {:registered, ^worker, _} -> [[10, 11], [40]]
      end

    IO.inspect({:uniq_pids, Enum.uniq([parent, worker, parent]) === [parent, worker]})
    key = {:owner, parent}

    IO.inspect(
      {:uniq_exact, Enum.uniq([1, 1.0, 1, key, key, [1], [1], 1.0]) === [1, 1.0, key, [1]]}
    )

    exercise_parallel(registry, :article, expected, :function)
    exercise_parallel(registry, :article, expected, :mfa)

    # Seed two known groups in this fixture's private registry. The barrier
    # below proves parallel execution regardless of the two owners' hashes.
    first_table = key_table(registry, 0)
    second_table = key_table(registry, 1)
    true = first_table !== second_table
    true = :ets.insert(first_table, {:two_groups, {parent, 10}})
    true = :ets.insert(first_table, {:two_groups, {parent, 11}})
    true = :ets.insert(second_table, {:two_groups, {worker, 40}})
    exercise_parallel(registry, :two_groups, [[10, 11], [40]], :function)
    exercise_parallel(registry, :two_groups, [[10, 11], [40]], :mfa)

    :ok =
      Registry.dispatch(
        registry,
        :article,
        fn entries ->
          send(parent, {:serial_group, self(), entry_values(entries)})
        end, parallel: false)

    serial =
      for _ <- expected do
        receive do
          {:serial_group, caller, values} -> {caller === parent, values}
        after
          0 -> {false, []}
        end
      end

    expected_serial = Enum.map(expected, fn values -> {true, values} end)
    IO.inspect({:serial, same_groups?(serial, expected_serial)})

    :ok =
      Registry.dispatch(registry, :missing, fn _ -> send(parent, :empty_callback) end,
        parallel: true
      )

    receive do
      :empty_callback -> IO.inspect(:unexpected_empty_callback)
    after
      0 -> IO.inspect(:empty_key)
    end

    send(worker, :finish)
    :normal = await_exit(worker, monitor)
    exercise_callback_exit(registry)
    exercise_single_partition(parent)
    IO.puts("complete")
  end

  defp key_table(registry, slot) do
    case :ets.lookup(registry, slot) do
      [{^slot, table, _}] when is_reference(table) -> table
      [{^slot, {_, table, _}}] when is_reference(table) -> table
      _ -> raise "unexpected Registry partition metadata"
    end
  end

  defp exercise_parallel(registry, key, expected, mode) do
    caller = self()

    coordinator =
      spawn(fn ->
        observed =
          for _ <- expected do
            receive do
              {:dispatch_group, task, values} -> {task, values}
            end
          end

        for {task, _} <- observed do
          send(task, {:released, self()})
        end

        tasks = Enum.map(observed, fn {task, _} -> task end)
        groups = Enum.map(observed, fn {_, values} -> values end)
        outside_caller = Enum.all?(tasks, fn task -> task !== caller end)
        one_task_per_group = length(Enum.uniq(tasks)) === length(expected)

        send(
          caller,
          {:verified, same_groups?(groups, expected), outside_caller, one_task_per_group}
        )
      end)

    case mode do
      :function ->
        :ok =
          Registry.dispatch(registry, key, fn entries -> report(entries, coordinator) end,
            parallel: true
          )

      :mfa ->
        :ok =
          Registry.dispatch(registry, key, {__MODULE__, :report, [coordinator]}, parallel: true)

      _ ->
        raise "unexpected Registry dispatch mode"
    end

    receive do
      {:verified, groups, separate, distinct} ->
        IO.inspect({key, mode, groups, separate, distinct})
    end
  end

  # At most two partitions are occupied by this fixture.
  defp same_groups?(observed, expected) do
    case observed === expected do
      true -> true
      _ -> Enum.reverse(observed) === expected
    end
  end

  def report(entries, coordinator) do
    send(coordinator, {:dispatch_group, self(), entry_values(entries)})

    receive do
      {:released, ^coordinator} -> :ok
    end
  end

  defp exercise_callback_exit(registry) do
    parent = self()
    {:ok, _} = Registry.register(registry, :failure, 99)

    {caller, reference} =
      spawn_monitor(fn ->
        Registry.dispatch(registry, :failure, fn entries -> fail(entries, parent) end,
          parallel: true
        )
      end)

    await_failure_callback(caller)
    IO.inspect({:linked_exit, await_exit(caller, reference) === {:shutdown, :dispatch_failure}})

    {caller, reference} =
      spawn_monitor(fn ->
        Process.flag(:trap_exit, true)
        reason = trapped_dispatch(registry, parent)

        receive do
          {:EXIT, _, {:shutdown, :dispatch_failure}} -> send(parent, {:trapped, reason})
        end
      end)

    await_failure_callback(caller)

    receive do
      {:trapped, :awaited_dispatch_failure} -> IO.inspect({:trapped_exit, true})
      {:trapped, _} -> IO.inspect({:trapped_exit, false})
    end

    :normal = await_exit(caller, reference)
    IO.inspect({:registration_retained, Registry.lookup(registry, :failure) === [{parent, 99}]})
  end

  defp await_failure_callback(caller) do
    receive do
      {:failing_callback, worker, [99]} when is_pid(worker) ->
        IO.inspect({:failed_outside_caller, worker !== caller})

      {:failing_callback, _, _} ->
        IO.inspect({:failed_outside_caller, false})
    end
  end

  defp await_exit(pid, reference) do
    receive do
      {:DOWN, ^reference, :process, ^pid, reason} -> reason
    end
  end

  defp trapped_dispatch(registry, parent) do
    Registry.dispatch(registry, :failure, fn entries -> fail(entries, parent) end, parallel: true)
  catch
    :exit, {{:shutdown, :dispatch_failure}, {Task, :await, [_, :infinity]}} ->
      :awaited_dispatch_failure
  end

  defp fail(entries, parent) do
    send(parent, {:failing_callback, self(), entry_values(entries)})
    :erlang.exit({:shutdown, :dispatch_failure})
  end

  defp exercise_single_partition(parent) do
    registry = :native_single_partition_dispatch
    {:ok, _} = Registry.start_link(keys: {:duplicate, :pid}, name: registry, partitions: 1)
    {:ok, _} = Registry.register(registry, :article, 5)

    :ok =
      Registry.dispatch(
        registry,
        :article,
        fn entries ->
          send(parent, {:single_group, self(), entry_values(entries)})
        end, parallel: true)

    receive do
      {:single_group, caller, values} -> IO.inspect({:single, caller === parent, values === [5]})
    after
      0 -> IO.inspect(:missing_single_group)
    end
  end

  defp entry_values(entries) do
    Enum.sort(for {pid, value} <- entries, is_pid(pid), is_integer(value), do: value)
  end
end
