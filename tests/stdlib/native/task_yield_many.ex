defmodule NativeTaskYieldManyContract do
  def main do
    first = Task.completed(:first)
    second = Task.completed(:second)
    IO.inspect(results(Task.yield_many([second, first, second])))
    IO.inspect(Task.yield_many([], :infinity))

    ready = Task.completed(:ready)
    spare = Task.completed(:spare)
    limited = Task.yield_many([spare, ready], timeout: 0, limit: 1, on_timeout: :kill_task)
    IO.inspect(results(limited))
    IO.inspect(Task.yield(spare, 0))

    pending = start_waiter()
    send(self(), :unrelated)
    IO.inspect(results(Task.yield_many([pending], 0)))
    receive do
      :unrelated -> IO.inspect(:kept_unrelated)
    end
    send(pending.pid, :release)
    IO.inspect(Task.await(pending))

    ignored = start_waiter()
    monitor = Process.monitor(ignored.pid)
    IO.inspect(results(Task.yield_many([ignored], timeout: 0, on_timeout: :ignore)))
    send(ignored.pid, :release)
    await_exit(monitor)
    IO.inspect(Task.yield(ignored, 0))

    killed = start_waiter()
    IO.inspect(results(Task.yield_many([killed], timeout: 0, on_timeout: :kill_task)))
    IO.inspect(Process.alive?(killed.pid))

    check_reasons()
  end

  defp results(tasks), do: Enum.map(tasks, fn {_task, result} -> result end)

  defp start_waiter do
    owner = self()
    task = Task.async(fn ->
      send(owner, {:ready, self()})
      receive do
        :release -> :released
      end
    end)
    worker = task.pid
    receive do
      {:ready, ^worker} -> :ok
    end
    task
  end

  defp await_exit(monitor) do
    receive do
      {:DOWN, ^monitor, :process, _, _} -> :ok
    end
  end

  defp check_reasons do
    local = pending_task()
    send(self(), {:DOWN, local.ref, :process, self(), :closed})
    IO.inspect(results(Task.yield_many([local], :infinity)))

    remote = pending_task()
    send(self(), {:DOWN, remote.ref, :process, {:worker, :isolated@beam}, :noconnection})
    IO.inspect(disconnected([remote]))

    unknown = pending_task()
    IO.inspect(invalid_timeout_action([unknown]) === :unknown)
  end

  defp pending_task do
    %Task{owner: self(), pid: nil, ref: make_ref(), mfa: {Task, :completed, 1}}
  end

  defp disconnected(tasks) do
    Task.yield_many(tasks, :infinity)
  catch
    :exit, {{:nodedown, node}, {Task, :yield_many, [^tasks, :infinity]}} -> {:nodedown, node}
  end

  defp invalid_timeout_action(tasks) do
    Task.yield_many(tasks, timeout: 0, on_timeout: :unknown)
  rescue
    error in CaseClauseError -> error.term
  end
end
