defmodule NativeTaskStartContextContract do
  def main do
    verify_start(:unlinked, [], [])
    Process.put(:"$ancestors", [:prior_ancestor])
    Process.put(:"$callers", [:prior_caller])
    verify_start(:linked, [:prior_ancestor], [:prior_caller])
    verify_child_spec()
    verify_supervised_job()
    verify_named_start(:unlinked)
    verify_named_start(:linked)
    IO.puts("completed")
  end

  defp verify_start(mode, expected_ancestors, expected_callers) do
    parent = self()
    callback = fn ->
      ancestors = :erlang.get(:"$ancestors")
      callers = :erlang.get(:"$callers")
      initial_call = :erlang.get(:"$initial_call")
      send(parent, {:ready, self(), ancestors, callers, initial_call})

      receive do
        :finish -> :ok
      end
    end

    {:ok, worker} = start(mode, callback)
    receive do
      {:ready, ^worker, ancestors, callers, initial_call} ->
        IO.inspect({mode, ancestors === [parent | expected_ancestors],
          callers === [parent | expected_callers], initial_call})
    end

    {:links, links} = Process.info(parent, :links)
    IO.inspect({:linked, :lists.member(worker, links)})
    reference = Process.monitor(worker)
    send(worker, :finish)

    receive do
      {:DOWN, ^reference, :process, ^worker, reason} -> IO.inspect({:worker_exit, reason})
    end
  end

  defp start(:unlinked, callback), do: Task.start(callback)
  defp start(:linked, callback), do: Task.start_link(callback)

  defp verify_child_spec do
    callback = fn -> 42 end
    %{id: Task, restart: :temporary, start: {Task, :start_link, [worker]}} =
      Task.child_spec(callback)

    IO.inspect({:child_callback, worker.()})
    %{id: id, restart: restart, start: start} = Task.child_spec(:argument)
    IO.inspect({:child_argument, id, restart, start})
  end

  defp verify_supervised_job do
    parent = self()
    callback = fn ->
      ancestors = Process.get(:"$ancestors")
      send(parent, {:job_ready, self(), ancestors})
      receive do
        :finish -> :ok
      end
    end
    {:ok, supervisor} = Supervisor.start_link(
      [%{id: Task, start: {Task, :start_link, [callback]}, restart: :temporary}],
      strategy: :one_for_one
    )

    receive do
      {:job_ready, worker, [^supervisor | _]} ->
        {:links, links} = Process.info(worker, :links)
        IO.inspect({:job_link, :lists.member(supervisor, links)})
        witness = Process.monitor(worker)
        send(worker, :finish)
        receive do
          {:DOWN, ^witness, :process, ^worker, reason} -> IO.inspect({:job_exit, reason})
        end

      {:job_ready, _worker, _ancestors} ->
        :erlang.error(:unexpected_job_context)
    end
  end

  defp verify_named_start(mode) do
    parent = self()
    IO.inspect({:argument, mode})
    {:ok, worker} = start_named(mode, [parent, mode])

    receive do
      {:named_ready, ^worker, initial_call, ^mode, target} ->
        IO.inspect({:named_context, initial_call, target})
    end

    {:links, links} = Process.info(parent, :links)
    IO.inspect({:named_link, :lists.member(worker, links)})
    reference = Process.monitor(worker)
    send(worker, :finish)
    receive do
      {:DOWN, ^reference, :process, ^worker, reason} -> IO.inspect({:named_exit, reason})
    end
  end

  defp start_named(:unlinked, arguments), do: Task.start(__MODULE__, :named_job, arguments)
  defp start_named(:linked, arguments), do: Task.start_link(NativeSecondTaskTarget, :worker, arguments)

  def named_job(parent, value) do
    send(parent, {:named_ready, self(), :erlang.get(:"$initial_call"), value, :unlinked_target})
    receive do
      :finish -> :ok
    end
  end
end

defmodule NativeSecondTaskTarget do
  def worker(parent, value) do
    send(parent, {:named_ready, self(), :erlang.get(:"$initial_call"), value, :linked_target})
    receive do
      :finish -> :ok
    end
  end
end
