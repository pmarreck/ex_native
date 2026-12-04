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

  defp unsupported_update(registry) do
    IO.inspect(Registry.update_value(registry, :job, fn value -> value end))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
