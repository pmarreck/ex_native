defmodule NativeTaskAwaitManyContract do
  def main do
    IO.inspect(reference_keys())
    owner = self()
    first = Task.completed("first")
    second = Task.completed("second")
    send(owner, :unrelated)
    IO.inspect(Task.await_many([second, first, second]))
    IO.inspect(take_unrelated())
    IO.inspect(Task.await_many([], 0))
    IO.inspect(Task.await_many([Task.async(fn -> "spawned" end)], :infinity))

    waiting = pending(owner)
    completed = Task.completed("before timeout")
    IO.inspect(await_exit([completed, waiting], 0))
    IO.inspect(reply_waiting(completed.ref))

    failing = pending(owner)
    send(owner, {:DOWN, make_ref(), :process, {nil, :other_node}, :unrelated})
    send(owner, {:DOWN, failing.ref, :process, {nil, :other_node}, {:shutdown, :worker}})
    IO.inspect(await_exit([failing], 5_000))
    IO.inspect(take_unrelated_down())

    disconnected = pending(owner)
    send(owner, {:DOWN, disconnected.ref, :process, {:worker, :remote_node}, :noconnection})
    IO.inspect(await_exit([disconnected], :infinity))

    child = spawn(fn -> :ok end)
    IO.inspect(wrong_owner([pending(child)]))
    :ok
  end

  defp reference_keys do
    first = make_ref()
    second = make_ref()
    table = Map.new([{first, :initial}, {second, :second}, {first, :updated}])
    nested = Map.put(%{}, {first, :nested}, :present)

    {
      map_size(table),
      :erlang.is_map_key(second, table),
      Map.fetch!(table, first),
      Map.get(Map.delete(table, first), first, :removed),
      Map.fetch!(nested, {first, :nested}),
      Map.get(nested, {second, :nested}, :missing)
    }
  end

  defp pending(owner) do
    %Task{owner: owner, pid: nil, ref: make_ref(), mfa: {Task, :completed, 1}}
  end

  defp await_exit(tasks, timeout) do
    Task.await_many(tasks, timeout)
  catch
    :exit, {reason, {Task, :await_many, [found, duration]}} ->
      {reason, found === tasks, duration === timeout}
  end

  defp take_unrelated do
    receive do
      :unrelated -> :unrelated
    end
  end

  defp reply_waiting(reference) do
    receive do
      {^reference, _} -> true
    after
      0 -> false
    end
  end

  defp take_unrelated_down do
    receive do
      {:DOWN, _, :process, {nil, :other_node}, :unrelated} -> :unrelated
    end
  end

  defp wrong_owner(tasks) do
    Task.await_many(tasks, :infinity)
  rescue
    ArgumentError -> :wrong_owner
  end
end
