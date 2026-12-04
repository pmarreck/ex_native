defmodule NativeTaskYieldIgnoreContract do
  def main do
    yield_first_then_reply()
    ignore_running()
    ignore_ready()
    IO.inspect(Task.yield(Task.completed(:ready)))
    IO.inspect(Task.ignore(Task.completed(:done)))
    IO.inspect(Task.ignore(completed_without_reply()))
    IO.inspect(invalid_timeout(Task.completed(:ready)))
    wrong_owner_checks()
    flush_queued_down()
    IO.inspect(yield_shutdown())
    IO.inspect(ignore_shutdown())
    IO.inspect(yield_disconnected())
    IO.inspect(ignore_disconnected())
    IO.inspect(await_disconnected())
  end

  defp yield_first_then_reply do
    parent = self()
    task = Task.async(fn ->
      receive do
        :finish -> 42
      end
    end)

    unrelated = make_ref()
    send(parent, {unrelated, :other_reply})
    IO.inspect(Task.yield(task, 0))
    send(task.pid, :finish)
    IO.inspect(Task.yield(task))
    IO.inspect(Task.yield(task, 0))

    receive do
      {^unrelated, :other_reply} -> IO.puts("kept unrelated reply")
    end
  end

  defp ignore_running do
    previous = Process.flag(:trap_exit, true)
    parent = self()
    task = Task.async(fn ->
      receive do
        :finish ->
          send(parent, :continued_after_ignore)
          12
      end
    end)

    pid = task.pid
    reference = task.ref
    monitor = Process.monitor(pid)
    IO.inspect(Task.ignore(task))
    {:links, links} = Process.info(parent, :links)
    IO.inspect(Enum.member?(links, pid))
    send(pid, :finish)

    receive do
      :continued_after_ignore -> IO.puts("ignored task continued")
    end

    receive do
      {:DOWN, ^monitor, :process, ^pid, :normal} -> IO.puts("ignored task finished")
    end

    receive do
      {^reference, _} -> IO.puts("unexpected ignored reply")
      {:DOWN, ^reference, :process, ^pid, _} -> IO.puts("unexpected ignored monitor")
      {:EXIT, ^pid, _} -> IO.puts("unexpected ignored link")
    after
      0 -> IO.puts("ignored alias and link cleared")
    end

    Process.flag(:trap_exit, previous)
  end

  defp wrong_owner_checks do
    owner = self()
    task = Task.completed(:ready)
    spawn(fn ->
      send(owner, {:wrong_owner, wrong_owner_yield(task), wrong_owner_ignore(task)})
    end)

    receive do
      {:wrong_owner, yielded, ignored} -> IO.inspect({yielded, ignored})
    end

    IO.inspect(Task.yield(task, :infinity))
  end

  defp wrong_owner_yield(task) do
    Task.yield(task, 0)
    false
  rescue
    error in ArgumentError -> Exception.message(error) === wrong_owner_message(task)
  end

  defp wrong_owner_ignore(task) do
    Task.ignore(task)
    false
  rescue
    error in ArgumentError -> Exception.message(error) === wrong_owner_message(task)
  end

  defp wrong_owner_message(task) do
    :erlang.iolist_to_binary([
      "task ", inspect(task), " must be queried from the owner but was queried from ", inspect(self())
    ])
  end

  defp invalid_timeout(task) do
    Task.yield(task, -1)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp flush_queued_down do
    task = Task.completed(:first_reply)
    reference = task.ref
    send(self(), {:DOWN, reference, :process, self(), :abnormal})
    IO.inspect(Task.yield(task, 0))

    receive do
      {:DOWN, ^reference, _, _, _} -> IO.puts("unexpected monitor after yield")
    after
      0 -> IO.puts("yield flushed queued monitor")
    end
  end

  defp yield_shutdown do
    previous = Process.flag(:trap_exit, true)
    task = Task.async(fn ->
      receive do
        :stop -> :erlang.exit(:shutdown)
      end
    end)

    pid = task.pid
    send(pid, :stop)
    outcome = Task.yield(task, :infinity)

    receive do
      {:EXIT, ^pid, :shutdown} -> :ok
    end

    Process.flag(:trap_exit, previous)
    outcome
  end

  defp ignore_shutdown do
    task = completed_without_reply()
    send(self(), {:DOWN, task.ref, :process, self(), :shutdown})
    Task.ignore(task)
  end

  defp ignore_ready do
    task = Task.async(fn ->
      receive do
        :finish -> :finished
      end
    end)

    pid = task.pid
    monitor = Process.monitor(pid)
    send(pid, :finish)

    receive do
      {:DOWN, ^monitor, :process, ^pid, :normal} -> IO.inspect(Task.ignore(task))
    end
  end

  defp yield_disconnected do
    task = completed_without_reply()
    send(self(), {:DOWN, task.ref, self(), self(), :noconnection})
    Task.yield(task, 0)
  catch
    :exit, {{:nodedown, peer}, {Task, :yield, [exited, 0]}} when peer === node() ->
      {:yield_nodedown, is_reference(exited.ref)}
  end

  defp ignore_disconnected do
    task = completed_without_reply()
    send(self(), {:DOWN, task.ref, :process, {:worker, :remote_peer}, :noconnection})
    Task.ignore(task)
  catch
    :exit, {{:nodedown, :remote_peer}, {Task, :ignore, [exited]}} ->
      {:ignore_nodedown, is_reference(exited.ref)}
  end

  defp await_disconnected do
    task = completed_without_reply()
    send(self(), {:DOWN, task.ref, :process, self(), :noconnection})
    Task.await(task, 0)
  catch
    :exit, {{:nodedown, peer}, {Task, :await, [exited, 0]}} when peer === node() ->
      {:await_nodedown, is_reference(exited.ref)}
  end

  defp completed_without_reply do
    task = Task.completed(:cleared)
    reference = task.ref

    receive do
      {^reference, :cleared} -> task
    end
  end
end
