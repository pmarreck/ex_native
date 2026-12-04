defmodule NativeRegistryTypedLockContract do
  def main do
    {:ok, _} = Registry.start_link(keys: :unique, name: :typed_unique_lock, partitions: 1)
    {:ok, _} = Registry.start_link(keys: {:duplicate, :pid}, name: :typed_duplicate_pid_lock, partitions: 1)
    {:ok, _} = Registry.start_link(keys: {:duplicate, :key}, name: :typed_duplicate_key_lock, partitions: 1)
    exercise(:typed_unique_lock)
    exercise(:typed_duplicate_pid_lock)
    exercise(:typed_duplicate_key_lock)
  end

  defp exercise(registry) do
    result =
      Registry.lock(registry, 1, fn ->
        Registry.lock(registry, 1.0, fn -> :independent_exact_numeric_keys end)
      end)

    IO.inspect({registry, result})

    key = {:job, ["compile", "publish"]}
    caller = self()
    worker = spawn(fn -> hold(registry, key, caller) end)
    reference = Process.monitor(worker)

    receive do
      {:held, ^worker} -> :ok
    end

    IO.inspect(Registry.lock(registry, {:job, ["compile"]}, fn -> :independent_composite_keys end))
    Process.exit(worker, :kill)

    receive do
      {:DOWN, ^reference, :process, ^worker, :killed} -> :ok
    end

    IO.inspect(Registry.lock(registry, key, fn -> :released_composite_key end))

    map_key = %{job: {"publish", 3}}
    release_on_error(registry, map_key)
    IO.inspect(Registry.lock(registry, map_key, fn -> :released_map_key end))
  end

  defp hold(registry, key, caller) do
    Registry.lock(registry, key, fn ->
      send(caller, {:held, self()})
      receive do
        :release -> :ok
      end
    end)
  end

  defp release_on_error(registry, key) do
    Registry.lock(registry, key, fn ->
      :erlang.error(RuntimeError.exception("callback failed"))
    end)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end
end
