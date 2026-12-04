defmodule NativeTaskShutdownContract do
  def main do
    completed = Task.completed(:complete)
    IO.inspect(Task.shutdown(completed))
    IO.inspect(Task.shutdown(completed, :brutal_kill))

    graceful = blocked(false)
    IO.inspect({Task.shutdown(graceful, :infinity), Process.alive?(graceful.pid)})

    forced = blocked(true)
    IO.inspect({Task.shutdown(forced, 0), Process.alive?(forced.pid)})

    brutal = blocked(true)
    IO.inspect({Task.shutdown(brutal, :brutal_kill), Process.alive?(brutal.pid)})

    returned = Task.async(fn -> :returned end)
    wait_for_exit(returned.pid)
    IO.inspect(Task.shutdown(returned))
    IO.inspect(Task.shutdown(returned))

    owned = blocked(false)
    owner = self()
    spawn(fn -> send(owner, {:ownership_check, wrong_owner(owned)}) end)

    receive do
      {:ownership_check, status} -> IO.inspect(status)
    end

    IO.inspect(Task.shutdown(owned, :brutal_kill))
  end

  defp blocked(trap_exit) do
    owner = self()

    task = Task.async(fn ->
      Process.flag(:trap_exit, trap_exit)
      send(owner, {:worker_ready, self()})

      receive do
        :release -> :released
      end
    end)

    pid = task.pid

    receive do
      {:worker_ready, ^pid} -> task
    end
  end

  defp wait_for_exit(pid) do
    reference = Process.monitor(pid)

    receive do
      {:DOWN, ^reference, :process, ^pid, _reason} -> :ok
    end
  end

  defp wrong_owner(task) do
    Task.shutdown(task, :brutal_kill)
    :unexpected_return
  rescue
    ArgumentError -> :wrong_owner
  end
end
