defmodule NativeProcessGroupLeaderContract do
  def direct do
    owner = self()
    initial = :erlang.group_leader()
    leader = waiting_process()
    assigned = :erlang.group_leader(leader, owner)
    current = :erlang.group_leader()
    restored = :erlang.group_leader(initial, owner)
    IO.inspect({assigned, current === leader, restored})
    stop(leader)
  end

  def main do
    owner = self()
    initial = :erlang.group_leader()
    child = waiting_process()
    leader = waiting_process()
    IO.inspect({is_pid(initial), Process.alive?(initial), initial === owner})

    {:group_leader, original_child_leader} = :erlang.process_info(child, :group_leader)
    IO.inspect(original_child_leader === initial)
    IO.inspect(Process.group_leader(tag("target evaluated", child), tag("leader evaluated", leader)))
    [group_leader: child_leader, trap_exit: traps] = Process.info(child, [:group_leader, :trap_exit])
    IO.inspect({child_leader === leader, traps})

    assigned = :erlang.group_leader(leader, owner)
    current = :erlang.group_leader()
    spawn(fn -> send(owner, {:descendant_leader, :erlang.group_leader()}) end)

    inherited =
      receive do
        {:descendant_leader, inherited} when is_pid(inherited) -> inherited
      end

    restored = :erlang.group_leader(initial, owner)
    IO.inspect({assigned, current === leader, inherited === leader, restored})

    stop(leader)
    {:group_leader, dead_leader} = Process.info(child, :group_leader)
    IO.inspect({dead_leader === leader, Process.alive?(dead_leader)})
    IO.inspect(:erlang.group_leader(dead_leader, child))
    IO.inspect(invalid_leader(child))
    stop(child)
    IO.inspect({invalid_target(initial, child), Process.info(child, [:group_leader])})
  end

  defp tag(label, value) do
    IO.puts(label)
    value
  end

  defp waiting_process do
    spawn(fn ->
      receive do
        :stop -> :ok
      end
    end)
  end

  defp stop(pid) do
    reference = Process.monitor(pid)
    send(pid, :stop)

    receive do
      {:DOWN, ^reference, :process, ^pid, :normal} -> :ok
    end
  end

  defp invalid_leader(pid) do
    :erlang.group_leader(:not_a_pid, pid)
  catch
    :error, :badarg -> :badarg
  end

  defp invalid_target(leader, pid) do
    :erlang.group_leader(leader, pid)
  catch
    :error, :badarg -> :badarg
  end
end
