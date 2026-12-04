defmodule NativeTaskLifecycleContract do
  def main do
    root = self()
    %Task{pid: worker, owner: ^root, ref: reference, mfa: {:erlang, :apply, 2}} =
      Task.async(fn ->
        send(root, {:task_waiting, self()})
        receive do
          :finish -> {:work, 42}
        end
      end)

    receive do
      {:task_waiting, ^worker} -> :ok
    end
    {:links, links} = Process.info(root, :links)
    IO.inspect(Enum.member?(links, worker))
    witness = Process.monitor(worker)
    send(worker, :finish)
    receive do
      {:DOWN, ^witness, :process, ^worker, :normal} -> :ok
    end
    receive do
      {^reference, {:work, 42}} -> IO.puts("reply survived worker exit")
    end
    Process.demonitor(reference, [:flush])
    IO.inspect(Process.unalias(reference))
    receive do
      {:DOWN, ^reference, :process, ^worker, _} -> :erlang.error(:unflushed_task_monitor)
    after
      0 -> :ok
    end

    completed = Task.completed(:ready)
    %Task{pid: nil, owner: ^root, ref: ready, mfa: {Task, :completed, 1}} = completed
    receive do
      {^ready, :ready} -> IO.puts("completed task posted its result")
    after
      0 -> :erlang.error(:missing_completed_task_reply)
    end
    description = :erlang.iolist_to_binary([
      "%Task{mfa: {Task, :completed, 1}, owner: ", inspect(root), ", pid: nil, ref: ", inspect(ready), "}"
    ])
    IO.inspect(inspect(completed) === description)
    IO.inspect(String.starts_with?(inspect(root), "#PID<"))
    IO.inspect(String.starts_with?(inspect(ready), "#Reference<"))
    verify_exit()
    IO.inspect(invalid_callback())
  end

  defp verify_exit do
    previous = Process.flag(:trap_exit, true)
    %Task{pid: worker, ref: reference} =
      Task.async(fn ->
        receive do
          :stop -> :erlang.exit(:shutdown)
        end
      end)
    send(worker, :stop)
    receive do
      {:DOWN, ^reference, :process, ^worker, :shutdown} -> IO.inspect(:monitored_shutdown)
    end
    receive do
      {:EXIT, ^worker, :shutdown} -> IO.inspect(:linked_shutdown)
    end
    Process.flag(:trap_exit, previous)
  end

  defp invalid_callback do
    apply(Task, :async, [:not_a_function])
  rescue
    FunctionClauseError -> :function_clause
  end
end
