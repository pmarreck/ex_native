defmodule NativeKeyPartitionedRegistryContract do
  def main do
    registry = :native_key_partition_fixture
    {:ok, _} = Registry.start_link(keys: {:duplicate, :key}, name: registry, partitions: 4)
    root = self()
    {:ok, job_partition} = Registry.register(registry, :job, 10)
    {:ok, ^job_partition} = Registry.register(registry, :job, 10)
    {:ok, ^job_partition} = Registry.register(registry, :job, 20)
    {:ok, separate_partition} = Registry.register(registry, :separate, 30)
    {:ok, _} = Registry.register(registry, :_, 50)
    IO.inspect(job_partition !== separate_partition)

    worker =
      spawn(fn ->
        {:ok, partition} = Registry.register(registry, :job, 40)
        send(root, {:ready, self(), partition})

        receive do
          :unregister -> :ok
        end

        :ok = Registry.unregister(registry, :job)
        send(root, {:unregistered, self()})
      end)

    receive do
      {:ready, ^worker, partition} -> IO.inspect(partition === job_partition)
    end

    IO.inspect(Enum.sort(values(Registry.lookup(registry, :job))))
    IO.inspect(values(Registry.lookup(registry, :_)))
    IO.inspect(Enum.sort(atom_keys(Registry.keys(registry, root))))
    IO.inspect(atom_keys(Registry.keys(registry, worker)))
    IO.inspect(Enum.sort(integers(Registry.values(registry, :job, root))))
    IO.inspect(integers(Registry.values(registry, :job, worker)))
    IO.inspect(Registry.count(registry))
    IO.inspect(Enum.sort(values(Registry.match(registry, :job, :"$1", [{:>, :"$1", 10}]))))
    IO.inspect(Registry.count_match(registry, :job, 10))
    IO.inspect(Registry.count_select(registry, [{{:job, :_, :_}, [], [true]}]))
    IO.inspect(Enum.sort(integers(Registry.select(registry, [{{:job, :_, :"$1"}, [], [:"$1"]}]))))

    :ok = Registry.dispatch(registry, :job, fn entries ->
      IO.inspect({self() === root, Enum.sort(values(entries))})
    end, parallel: true)

    :ok = Registry.dispatch(registry, :missing, fn _ -> IO.puts("unexpected entry") end, parallel: true)
    mfa_dispatch(registry)
    unsupported_update(registry)
    :ok = Registry.unregister_match(registry, :job, 10)
    IO.inspect(Enum.sort(values(Registry.lookup(registry, :job))))
    IO.inspect(Enum.sort(atom_keys(Registry.keys(registry, root))))
    :ok = Registry.unregister(registry, :job)
    IO.inspect(Enum.sort(atom_keys(Registry.keys(registry, root))))
    IO.inspect(values(Registry.lookup(registry, :job)))
    send(worker, :unregister)
    receive do
      {:unregistered, ^worker} -> :ok
    end
    IO.inspect(Registry.lookup(registry, :job) === [])
    IO.inspect(Registry.count(registry))
  end

  defp atom_keys(keys), do: Enum.map(keys, fn key when is_atom(key) -> key end)
  defp integers(values), do: Enum.map(values, fn value when is_integer(value) -> value end)
  defp values(entries), do: Enum.map(entries, fn {_, value} when is_integer(value) -> value end)

  defp mfa_dispatch(registry) do
    root = self()
    :ok = Registry.dispatch(registry, :job, {__MODULE__, :mfa_without_arguments, []})
    :ok = Registry.dispatch(
      registry, :job, {__MODULE__, :mfa_with_arguments, [root, dispatch_argument(root, :present)]},
      parallel: true
    )
    receive do
      {:prepared, :present} -> :ok
    end
    receive do
      {:mfa, :present, true, [10, 10, 20, 40]} -> IO.puts("MFA ran once with all entries in the caller")
      {:mfa, :present, _, _} ->
        :erlang.error(:wrong_mfa_entries_or_process)
    end

    :ok = Registry.dispatch(
      registry, :missing, {__MODULE__, :mfa_with_arguments, [root, dispatch_argument(root, :missing)]}
    )
    receive do
      {:prepared, :missing} -> :ok
    end
    receive do
      {:mfa, _, _, _} -> :erlang.error(:unexpected_mfa_invocation)
      {:prepared, _} -> :erlang.error(:extra_mfa_argument_evaluation)
    after
      0 -> IO.puts("no MFA invocation for missing key")
    end
  end

  def mfa_without_arguments(entries), do: IO.inspect({:mfa_no_arguments, Enum.sort(values(entries))})

  def mfa_with_arguments(entries, caller, tag) do
    send(caller, {:mfa, tag, self() === caller, Enum.sort(values(entries))})
  end

  defp dispatch_argument(caller, tag) do
    send(caller, {:prepared, tag})
    tag
  end

  defp unsupported_update(registry) do
    IO.inspect(Registry.update_value(registry, :job, fn value -> value end))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
