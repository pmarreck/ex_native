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
    check_reply_precedence()
    check_shared_timeout()
    check_non_owner()
    check_zero_limit()
    check_ordered_batch()
    check_remote_deadline()
    check_bad_deadline()
    IO.puts("completed")
  end

  defp results(tasks), do: Enum.map(tasks, fn {_task, result} -> result end)

  defp start_waiter do
    owner = self()

    task =
      Task.async(fn ->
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

  defp check_reply_precedence do
    task = pending_task()
    reference = task.ref
    unrelated = make_ref()
    send(self(), {reference, :value})
    send(self(), {:DOWN, reference, :process, self(), :late})
    send(self(), {:DOWN, unrelated, :process, self(), :unrelated})
    IO.inspect({:reply_precedence, results(Task.yield_many([task], 0))})

    remaining =
      receive do
        {:DOWN, ^reference, :process, _, :late} -> :late_down_remained
        {:DOWN, ^unrelated, :process, _, :unrelated} -> :unrelated_down_retained
      after
        0 -> :unrelated_down_lost
      end

    IO.inspect(remaining)
  end

  defp check_shared_timeout do
    first = start_waiter()
    second = start_waiter()
    ready = Task.completed(:already_done)
    tasks = Task.yield_many([first, ready, second], timeout: 5, on_timeout: :nothing)
    IO.inspect({:shared_timeout, results(tasks)})
    send(first.pid, :release)
    send(second.pid, :release)
    IO.inspect({Task.await(first), Task.await(second)})
  end

  defp check_non_owner do
    owner =
      spawn(fn ->
        receive do
          :release -> :ok
        end
      end)

    monitor = Process.monitor(owner)
    task = %Task{owner: owner, pid: nil, ref: make_ref(), mfa: {Task, :completed, 1}}
    IO.inspect({:non_owner, wrong_owner(task)})
    send(owner, :release)
    await_exit(monitor)
  end

  defp wrong_owner(task) do
    Task.yield_many([task], :infinity)
  rescue
    error in ArgumentError ->
      expected =
        <<"task ", inspect(task)::binary, " must be queried from the owner but was queried from ",
          inspect(self())::binary>>

      Exception.message(error) === expected
  end

  defp check_zero_limit do
    waiting = start_waiter()
    ready = Task.completed(:untouched)
    yields = Task.yield_many([waiting, ready], limit: 0, timeout: 0, on_timeout: :kill_task)
    IO.inspect({:zero_limit, results(yields), Process.alive?(waiting.pid)})
    IO.inspect({:still_ready, Task.yield(ready, 0)})
    send(waiting.pid, :release)
    IO.inspect({:still_waiting, Task.await(waiting)})

    exceeded = Task.completed(:below_limit)
    IO.inspect({:below_limit, results(Task.yield_many([exceeded], limit: 7, timeout: :infinity))})
  end

  defp check_ordered_batch do
    first = pending_task()
    second = pending_task()
    third = pending_task()
    send(self(), {:DOWN, third.ref, :process, self(), :normal})
    send(self(), {first.ref, :ready})
    IO.inspect({:ordered, results(Task.yield_many([first, second, third], 0))})

    first = pending_task()
    second = pending_task()
    third = pending_task()
    send(self(), {:DOWN, third.ref, :process, self(), :normal})
    send(self(), {first.ref, :later})

    IO.inspect(
      {:limited, results(Task.yield_many([first, second, third], limit: 1, timeout: :infinity))}
    )

    IO.inspect({:remaining_reply, Task.yield(first, 0)})
  end

  defp check_remote_deadline do
    remote = pending_task()
    untouched = pending_task()
    send(self(), {:DOWN, remote.ref, :process, {:worker, :isolated@beam}, :noconnection})
    send(self(), {untouched.ref, :still_queued})
    IO.inspect({:finite_disconnect, disconnect_at_deadline([untouched, remote])})
    IO.inspect({:after_disconnect, Task.yield(untouched, 0)})
  end

  defp disconnect_at_deadline(tasks) do
    Task.yield_many(tasks, timeout: 60_000)
  catch
    :exit, {{:nodedown, node}, {Task, :yield_many, [^tasks, 60_000]}} -> {:nodedown, node}
  end

  defp check_bad_deadline do
    IO.inspect({:negative_timeout, invalid_deadline(-1)})
    IO.inspect({:float_timeout, invalid_deadline(3.5)})
    IO.inspect({:atom_timeout, invalid_deadline(:later)})
    IO.inspect({:oversized_timeout, invalid_deadline(11_529_215_046_068_469_760)})
  end

  defp invalid_deadline(timeout) do
    Task.yield_many([], timeout: timeout)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
