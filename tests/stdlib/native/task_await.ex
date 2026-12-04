defmodule NativeTaskAwaitContract do
  def main do
    root = self()
    async = start_task(root)
    %Task{pid: pid, ref: reference, owner: ^root, mfa: {:erlang, :apply, 2}} = async
    IO.inspect(is_reference(reference))
    receive do
      {:task_waiting, ^pid} -> :ok
    end
    {:links, links} = Process.info(root, :links)
    IO.inspect(Enum.member?(links, pid))
    unrelated = make_ref()
    send(root, {unrelated, :other_reply})
    send(pid, :finish)
    IO.inspect(Task.await(async, :infinity))
    receive do
      {^unrelated, reply} when is_atom(reply) -> IO.inspect(reply)
    end

    completed = Task.completed({:ok, 12})
    %Task{pid: nil, owner: ^root, ref: ref, mfa: {Task, :completed, 1}} = completed
    IO.inspect(is_reference(ref))
    worker = spawn(fn -> send(root, {:wrong_owner, wrong_owner(completed)}) end)
    receive do
      {:wrong_owner, outcome} when is_atom(outcome) -> IO.inspect(outcome)
    end
    IO.inspect(is_pid(worker))
    IO.inspect(Task.await(completed))
    IO.inspect(timeout(completed))
    IO.inspect(Task.await(Task.completed(:ready), 0))
    IO.inspect(invalid_timeout(Task.completed(:ready)))
    IO.inspect(killed_task())
  end

  defp start_task(root) do
    Task.async(fn ->
      send(root, {:task_waiting, self()})
      receive do
        :finish -> 42
      end
    end)
  end

  defp wrong_owner(task) do
    Task.await(task, 0)
  rescue
    error in ArgumentError ->
      expected = :erlang.iolist_to_binary([
        "task ", inspect(task), " must be queried from the owner but was queried from ", inspect(self())
      ])
      Exception.message(error) === expected
  end

  defp timeout(task) do
    Task.await(task, 0)
  catch
    :exit, {:timeout, {Task, :await, [exited, 0]}} when exited.ref === task.ref -> :timeout
  end

  defp invalid_timeout(task) do
    Task.await(task, -1)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp killed_task do
    previous = Process.flag(:trap_exit, true)
    task = Task.async(fn ->
      receive do
        :stop -> :erlang.exit(:shutdown)
      end
    end)
    send(task.pid, :stop)
    outcome = await_shutdown(task)
    pid = task.pid
    receive do
      {:EXIT, ^pid, :shutdown} -> :ok
    end
    Process.flag(:trap_exit, previous)
    outcome
  end

  defp await_shutdown(task) do
    Task.await(task, :infinity)
  catch
    :exit, {:shutdown, {Task, :await, [exited, :infinity]}} when exited.ref === task.ref -> :shutdown
  end
end
