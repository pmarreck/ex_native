defmodule NativeProcessMonitorInformationContract do
  def main do
    owner = self()
    IO.inspect(Process.info(owner, :monitors))
    worker = spawn(fn ->
      receive do
        :finish -> :ok
      end
    end)

    Process.register(worker, :native_monitored_process)
    first = Process.monitor(worker)
    named = :erlang.monitor(:process, :native_monitored_process)
    second = :erlang.monitor(:process, worker)

    {:monitors, monitors} = Process.info(owner, :monitors)
    [monitors: snapshot, trap_exit: trap_exit] = :erlang.process_info(owner, [:monitors, :trap_exit])
    IO.inspect({summary(monitors, worker), summary(snapshot, worker), trap_exit})
    Process.unregister(:native_monitored_process)
    {:monitors, unregistered} = :erlang.process_info(owner, :monitors)
    IO.inspect(summary(unregistered, worker))

    IO.inspect(Process.demonitor(first, [:flush]))
    {:monitors, after_demonitor} = Process.info(owner, :monitors)
    IO.inspect(summary(after_demonitor, worker))
    send(worker, :finish)

    receive do
      {:DOWN, ^second, :process, ^worker, :normal} -> IO.puts("pid monitor notified")
    end

    receive do
      {:DOWN, ^named, :process, {:native_monitored_process, _}, :normal} ->
        IO.puts("name monitor notified")
    end

    IO.inspect(Process.info(owner, :monitors))
    IO.inspect(Process.info(worker, :monitors))
    IO.inspect(:erlang.process_info(worker, [:monitors]))
  end

  defp summary(monitors, worker) do
    direct = Enum.count(monitors, fn monitor -> monitor === {:process, worker} end)
    named = Enum.count(monitors, fn monitor ->
      monitor === {:process, {:native_monitored_process, node()}}
    end)
    {length(monitors), direct, named}
  end
end
