defmodule NativeRegistryLockContract do
  def main do
    registry = :native_lock_fixture
    {:ok, _} = Registry.start_link(keys: :unique, name: registry)
    caller = self()
    IO.inspect(Registry.lock(registry, :job, fn -> self() === caller end))
    callback_error(registry)
    IO.inspect(Registry.lock(registry, :job, fn -> :released_after_error end))

    holder = hold(registry, :job, caller)
    monitor = Process.monitor(holder)
    receive do {:held, ^holder} -> :ok end
    IO.inspect(Registry.lock(registry, :other, fn -> :independent end))
    send(holder, :release)
    receive do {:DOWN, ^monitor, :process, ^holder, :normal} -> :ok end
    IO.inspect(Registry.lock(registry, :job, fn -> :released_normally end))

    holder = hold(registry, :job, caller)
    monitor = Process.monitor(holder)
    receive do {:held, ^holder} -> :ok end
    Process.exit(holder, :kill)
    receive do {:DOWN, ^monitor, :process, ^holder, :killed} -> :ok end
    IO.inspect(Registry.lock(registry, :job, fn -> :released_after_exit end))
  end

  defp callback_error(registry) do
    Registry.lock(registry, :job, fn ->
      :erlang.error(RuntimeError.exception("failed work"))
    end)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  defp hold(registry, key, caller) do
    spawn(fn ->
      Registry.lock(registry, key, fn ->
        send(caller, {:held, self()})
        receive do :release -> :ok end
      end)
    end)
  end
end
