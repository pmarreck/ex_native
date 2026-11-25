defmodule NativeActorRaces do
  def main do
    owner = self()
    Process.flag(:trap_exit, true)
    sibling = spawn(fn ->
      receive do
        :probe -> send(owner, {:alive, self()})
      end
    end)

    for _ <- 1..128 do
      registration_race()
      monitor_race()
      unlink_race(true)
      unlink_race(false)
    end

    receive do
      {:EXIT, _, _} -> raise "unexpected late link signal"
    after
      0 -> :ok
    end

    send(sibling, :probe)

    receive do
      {:alive, ^sibling} -> IO.puts("registration, monitor, and unlink races passed")
    after
      3_000 -> raise "sibling lost progress"
    end
  end

  defp registration_race do
    parent = self()
    {first, first_monitor} = spawn_monitor(fn -> register_contestant(parent) end)
    {second, second_monitor} = spawn_monitor(fn -> register_contestant(parent) end)
    await_ready(first)
    await_ready(second)
    send(first, :register)
    send(second, :register)

    winner =
      case {registration_result(first), registration_result(second)} do
        {:won, :lost} -> first
        {:lost, :won} -> second
        _ -> raise "registration did not pick exactly one owner"
      end

    ^winner = Process.whereis(:exnative_race_registration)
    send(first, :done)
    send(second, :done)
    await_down(first_monitor, first, :normal)
    await_down(second_monitor, second, :normal)
    nil = Process.whereis(:exnative_race_registration)
  end

  defp register_contestant(parent) do
    send(parent, {:ready, self()})

    receive do
      :register -> :ok
    end

    result =
      try do
        Process.register(self(), :exnative_race_registration)
        :won
      rescue
        ArgumentError -> :lost
      end

    send(parent, {:result, self(), result})

    receive do
      :done -> :ok
    end
  end

  defp await_ready(pid) do
    receive do
      {:ready, ^pid} -> :ok
    after
      3_000 -> raise "registration contestant did not start"
    end
  end

  defp registration_result(pid) do
    receive do
      {:result, ^pid, result} -> result
    after
      3_000 -> raise "registration contestant did not report"
    end
  end

  defp monitor_race do
    child = spawn(fn -> receive do :exit -> :ok end end)
    canceled = Process.monitor(child)
    retained = Process.monitor(child)

    send(child, :exit)
    Process.demonitor(canceled, [:flush, :info])
    await_down(retained, child, :normal)

    receive do
      {:DOWN, ^canceled, :process, ^child, _reason} ->
        raise "canceled monitor delivered a late notification"
    after
      0 -> :ok
    end

    late = Process.monitor(child)
    await_down(late, child, :noproc)
  end

  defp unlink_race(detach_first) do
    child = spawn_link(fn -> receive do :go -> exit(:finished) end end)
    retained = Process.monitor(child)

    if detach_first do
      true = Process.unlink(child)
      send(child, :go)
    else
      send(child, :go)
      true = Process.unlink(child)
    end

    await_down(retained, child, :finished)

    receive do
      {:EXIT, ^child, :finished} ->
        if detach_first, do: raise("unlinked child delivered a signal")
    after
      0 -> :ok
    end

    receive do
      {:EXIT, ^child, _reason} -> raise "duplicate link signal"
    after
      0 -> :ok
    end
  end

  defp await_down(reference, pid, reason) do
    receive do
      {:DOWN, ^reference, :process, ^pid, ^reason} -> :ok
    after
      3_000 -> raise "missing monitor event"
    end
  end
end
